//! Preserve the identity of native bows carrying a Foundry weapon profile.
use mod_api::*;

struct CustomData;
impl Component for CustomData {
    type Value = Tag;
    fn id(&self) -> &str { "minecraft:custom_data" }
    fn decode(&self, value: &Tag) -> Option<Tag> { Some(value.clone()) }
    fn encode(&self, value: Tag) -> Tag { value }
}

fn profile_from_tag(tag: &Tag) -> Option<String> {
    let Tag::Compound(root) = tag else { return None };
    let Tag::Compound(foundry) = root.get(&JavaString::from("foundry_settlements"))? else { return None };
    let Tag::String(profile) = foundry.get(&JavaString::from("weapon_profile"))? else { return None };
    let profile = profile.to_string().ok()?;
    profile.strip_prefix("foundry_settlements:").filter(|name| !name.is_empty())?;
    Some(profile)
}

pub(crate) fn profile(stack: &ItemStackView<'_>) -> Option<String> {
    profile_from_tag(&stack.get(&CustomData)?)
}

fn mixed(left: Option<&str>, right: Option<&str>) -> bool {
    (left.is_some() || right.is_some()) && left != right
}

fn mixed_bows(host: &dyn Host, left: &ItemStack, right: Option<&ItemStack>) -> bool {
    let Some(right) = right else { return false };
    if left.item().id(host) != Some("minecraft:bow") || right.item().id(host) != Some("minecraft:bow") { return false; }
    let left = profile(&ItemStackView::from_stack(left));
    let right = profile(&ItemStackView::from_stack(right));
    mixed(left.as_deref(), right.as_deref())
}

pub fn anvil(host: HostSide<'_>, event: &AnvilUpdateEvent<'_>) -> Flow {
    let blocked = match host {
        HostSide::Server(h) => mixed_bows(h, event.inputs.left, event.inputs.right),
        HostSide::Client(h) => mixed_bows(h, event.inputs.left, event.inputs.right),
    };
    if blocked { Flow::Cancel } else { Flow::Continue }
}

pub fn grindstone(host: &dyn Host, event: &GrindstonePlaceEvent<'_>) -> Flow {
    let blocked = event.inputs.top.is_some_and(|top| mixed_bows(host, top, event.inputs.bottom));
    if blocked { Flow::Cancel } else { Flow::Continue }
}

struct BowPart;
#[mod_api::sunrise_part]
impl ItemPart for BowPart {
    fn is_combine_repairable(&self, _context: &dyn LoopContext, event: &mut IsCombineRepairableEvent<'_>) {
        if profile(&event.stack).is_some() { event.repairable = false; }
    }
}

pub fn register(r: &mut dyn Registrar) {
    let key = r.item_key("minecraft:bow");
    r.item_part(key, BowPart);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn data(namespace: &str, value: Tag) -> Tag {
        Tag::Compound(Compound::from([(JavaString::from(namespace), Tag::Compound(Compound::from([
            (JavaString::from("weapon_profile"), value),
        ])))]))
    }
    #[test]
    fn profile_reader_requires_our_namespace_and_namespaced_value() {
        assert_eq!(profile_from_tag(&data("foundry_settlements", Tag::String("foundry_settlements:short_bow".into()))).as_deref(), Some("foundry_settlements:short_bow"));
        assert_eq!(profile_from_tag(&data("other", Tag::String("foundry_settlements:short_bow".into()))), None);
        assert_eq!(profile_from_tag(&data("foundry_settlements", Tag::String("other:short_bow".into()))), None);
        assert_eq!(profile_from_tag(&data("foundry_settlements", Tag::Int(1))), None);
    }
    #[test]
    fn mixed_identities_only() {
        assert!(!mixed(None, None));
        assert!(!mixed(Some("a"), Some("a")));
        assert!(mixed(Some("a"), None));
        assert!(mixed(None, Some("a")));
        assert!(mixed(Some("a"), Some("b")));
    }
}
