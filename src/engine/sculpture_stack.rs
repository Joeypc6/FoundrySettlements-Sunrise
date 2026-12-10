//! Exact sculpture material identity stored alongside existing custom item data.

use crate::core::sculpture_materials;
use mod_api::*;

const CUSTOM_DATA: &str = "minecraft:custom_data";
const MATERIAL: &str = "foundry_settlements:sculpture_material";

fn valid_id(id: &str) -> bool {
    let mut parts = id.split(':');
    let valid = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b'/'));
    let Some(first) = parts.next() else { return false };
    valid(first) && parts.next().is_none_or(valid) && parts.next().is_none()
}

/// `Ok(None)` is a legacy generic stack; `Err(())` is malformed custom data or payload.
pub fn resource_material(host: &dyn Host, resource: &ItemResource) -> Result<Option<String>, ()> {
    let id = ComponentId::new(CUSTOM_DATA).ok_or(())?;
    let Some(data) = resource.value(host, &id) else { return Ok(None) };
    let Tag::Compound(fields) = data else { return Err(()) };
    let Some(value) = fields.get(&JavaString::from(MATERIAL)) else { return Ok(None) };
    let Tag::String(value) = value else { return Err(()) };
    let value = value.to_string().map_err(|_| ())?;
    if !valid_id(&value) { return Err(()); }
    Ok(Some(value))
}

/// Returns the exact tagged resource, or refuses unknown, noncanonical, or malformed input.
pub fn with_material(host: &dyn Host, resource: &ItemResource, material_id: &str) -> Option<ItemResource> {
    if !valid_id(material_id) || sculpture_materials::resolve(material_id)?.id != material_id { return None; }
    resource_material(host, resource).ok()?;
    let id = ComponentId::new(CUSTOM_DATA)?;
    let mut fields = match resource.value(host, &id) {
        None => Compound::new(),
        Some(Tag::Compound(fields)) => fields,
        _ => return None,
    };
    fields.insert(JavaString::from(MATERIAL), Tag::String(material_id.into()));
    let tagged = resource.with_component(host, &id, Tag::Compound(fields)).ok()?;
    (resource_material(host, &tagged).ok().flatten().as_deref() == Some(material_id)).then_some(tagged)
}

/// Builds an exact stack without changing its count or dropping any existing components.
pub fn material_stack(host: &dyn Host, stack: &ItemStack, material_id: &str) -> Option<ItemStack> {
    with_material(host, &ItemResource::of(stack), material_id)?.to_stack(stack.count())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;

    fn setup() -> (FakeHost, ItemResource) {
        let mut host = FakeHost::new();
        let id = Identifier::parse("foundry_settlements:sculpture_small").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        let resource = ItemResource::of(&ItemStack::of(host.item_key(&id).unwrap()));
        (host, resource)
    }

    #[test]
    fn exact_stack_retains_other_components_and_custom_data() {
        let (host, plain) = setup();
        let data = ComponentId::new(CUSTOM_DATA).unwrap();
        let name = ComponentId::new("minecraft:custom_name").unwrap();
        let existing = plain.with_component(&host, &data, Tag::compound([("foreign", Tag::Int(42))])).unwrap()
            .with_component(&host, &name, Tag::String("keepsake".into())).unwrap();
        let stack = existing.to_stack(3).unwrap();
        let tagged = material_stack(&host, &stack, "granite").unwrap();
        let resource = ItemResource::of(&tagged);
        assert_eq!(tagged.count(), 3);
        assert_eq!(resource_material(&host, &resource), Ok(Some("granite".into())));
        assert_eq!(resource.component(&name), existing.component(&name));
        assert_eq!(resource.component(&data).unwrap().get("foreign"), Some(&Tag::Int(42)));
        assert_eq!(resource_material(&host, &plain), Ok(None));
        assert!(!plain.matches(&tagged));
        assert!(resource.matches(&tagged));
        assert!(!resource.matches(&material_stack(&host, &stack, "diorite").unwrap()));
    }

    #[test]
    fn refuses_malformed_payload_and_noncanonical_material() {
        let (host, plain) = setup();
        let id = ComponentId::new(CUSTOM_DATA).unwrap();
        for payload in [Tag::Int(1), Tag::String("".into()), Tag::String("bad:ID".into())] {
            let malformed = plain.with_component(&host, &id, Tag::compound([(MATERIAL, payload)])).unwrap();
            assert_eq!(resource_material(&host, &malformed), Err(()));
            assert!(with_material(&host, &malformed, "stone").is_none());
        }
        for value in ["", "wood", "STONE", "no_such_material"] {
            assert!(with_material(&host, &plain, value).is_none());
        }
    }
}
