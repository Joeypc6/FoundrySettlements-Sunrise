//! Preserve the identity of native bows carrying a Foundry weapon profile.
use mod_api::*;

struct CustomData;
impl Component for CustomData {
    type Value = Tag;
    fn id(&self) -> &str { "minecraft:custom_data" }
    fn decode(&self, value: &Tag) -> Option<Tag> { Some(value.clone()) }
    fn encode(&self, value: Tag) -> Tag { value }
}

fn profile_from_tag(tag: &Tag, is_bow: impl FnOnce(&str) -> bool) -> Option<String> {
    let Tag::Compound(root) = tag else { return None };
    let Tag::Compound(foundry) = root.get(&JavaString::from("foundry_settlements"))? else { return None };
    let Tag::String(profile) = foundry.get(&JavaString::from("weapon_profile"))? else { return None };
    let profile = profile.to_string().ok()?;
    let ours = profile.strip_prefix("foundry_settlements:").is_some_and(|name| !name.is_empty());
    (ours || is_bow(&profile)).then_some(profile)
}

pub(crate) fn profile(stack: &ItemStackView<'_>) -> Option<String> {
    profile_from_tag(&stack.get(&CustomData)?, super::weapon_profiles::is_bow)
}

fn penetration(direct: Option<&str>, item: Option<&str>, profile: Option<&str>, resolve: impl FnOnce(&str) -> Option<f64>) -> Option<f64> {
    if !matches!(direct, Some("minecraft:arrow" | "minecraft:spectral_arrow")) || item != Some("minecraft:bow") { return None; }
    let value = resolve(profile?)?;
    (value.is_finite() && (0.0..=1.0).contains(&value)).then_some(value)
}

fn armor_reduction(amount: f32, penetration: f64) -> f32 {
    amount * (1.0 - penetration as f32)
}

pub fn incoming(host: &dyn HitHost, event: &mut LivingIncomingDamageEvent<'_>) {
    let weapon = event.weapon.as_ref();
    let profile = weapon.and_then(|stack| profile(stack));
    let item = weapon.and_then(|stack| host.item_id_of(stack.item()));
    let Some(penetration) = penetration(event.source.direct_type, item, profile.as_deref(), |id| {
        super::weapon_profiles::resolved_equipment_stats(id).map(|(profile, _)| profile.penetration)
    }) else { return };
    event.container.add_reduction_modifier(Reduction::Armor, move |_, amount| armor_reduction(amount, penetration));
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

const VANILLA_BOW_USE_DURATION: i32 = 72_000;

fn resolved_use_duration(current: i32, has_profile: bool) -> i32 {
    if current == 0 && has_profile { VANILLA_BOW_USE_DURATION } else { current }
}

struct BowPart;
#[mod_api::sunrise_part]
impl ItemPart for BowPart {
    fn is_combine_repairable(&self, _context: &dyn LoopContext, event: &mut IsCombineRepairableEvent<'_>) {
        if profile(&event.stack).is_some() { event.repairable = false; }
    }
    // Sunrise's item_draw.rs seeds use_duration from minecraft:item_model, so reskinned bows start at 0 and never reach the pull thresholds.
    fn use_duration(&self, _host: &dyn Host, event: &mut UseDurationEvent<'_>) {
        event.duration = resolved_use_duration(event.duration, profile(&ItemStackView::from_stack(event.stack)).is_some());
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
        let none = |_: &str| false;
        assert_eq!(profile_from_tag(&data("foundry_settlements", Tag::String("foundry_settlements:short_bow".into())), none).as_deref(), Some("foundry_settlements:short_bow"));
        assert_eq!(profile_from_tag(&data("other", Tag::String("foundry_settlements:short_bow".into())), none), None);
        assert_eq!(profile_from_tag(&data("foundry_settlements", Tag::String("other:short_bow".into())), none), None);
        assert_eq!(profile_from_tag(&data("foundry_settlements", Tag::Int(1)), none), None);
        let pack = |p: &str| p == "other:short_bow";
        assert_eq!(profile_from_tag(&data("foundry_settlements", Tag::String("other:short_bow".into())), pack).as_deref(), Some("other:short_bow"));
    }
    #[test]
    fn profiled_bow_keeps_vanilla_use_duration() {
        assert_eq!(resolved_use_duration(0, true), 72_000);
        assert_eq!(resolved_use_duration(72_000, true), 72_000);
        assert_eq!(resolved_use_duration(0, false), 0);
        assert_eq!(resolved_use_duration(200, true), 200);
    }
    #[test]
    fn mixed_identities_only() {
        assert!(!mixed(None, None));
        assert!(!mixed(Some("a"), Some("a")));
        assert!(mixed(Some("a"), None));
        assert!(mixed(None, Some("a")));
        assert!(mixed(Some("a"), Some("b")));
    }

    #[test]
    fn only_profiled_bow_arrows_modify_armor_reduction() {
        let mut profiles = crate::core::weapon_profiles::Registry::default();
        let id = "foundry_settlements:short_bow";
        profiles.insert_json(id, include_str!("../../data/foundry_settlements/foundry_weapons/short_bow.json"), |_| true).unwrap();
        let resolve = |name: &str| profiles.get(name).map(|p| p.penetration);
        let fraction = penetration(Some("minecraft:arrow"), Some("minecraft:bow"), Some(id), resolve).unwrap();
        assert!((armor_reduction(8.0, fraction) - 6.72).abs() < 1e-5);
        assert_eq!(armor_reduction(8.0, 0.0), 8.0);
        assert_eq!(armor_reduction(8.0, 1.0), 0.0);
        assert!(penetration(Some("minecraft:spectral_arrow"), Some("minecraft:bow"), Some(id), resolve).is_some());
        assert!(penetration(Some("minecraft:player"), Some("minecraft:bow"), Some(id), resolve).is_none());
        assert!(penetration(Some("minecraft:arrow"), Some("minecraft:crossbow"), Some(id), resolve).is_none());
        assert!(penetration(Some("minecraft:arrow"), Some("minecraft:bow"), None, resolve).is_none());
        assert!(penetration(Some("minecraft:arrow"), Some("minecraft:bow"), Some("foundry_settlements:unknown"), resolve).is_none());
    }
}
