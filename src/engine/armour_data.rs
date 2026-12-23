use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, Mutex, RwLock};

use mod_api::*;

use crate::core::Slot;
use crate::core::armour_data::{
    ArmourEntry, ArmourRegistry, FOLDER, FallbackLogOnce, estimate_from_points,
};
use crate::core::body::Kind;
use crate::core::body_armour::Armour;

static DATA: LazyLock<RwLock<Arc<ArmourRegistry>>> =
    LazyLock::new(|| RwLock::new(Arc::new(ArmourRegistry::shipped())));
static FALLBACK_LOGGED: LazyLock<Mutex<FallbackLogOnce>> =
    LazyLock::new(|| Mutex::new(FallbackLogOnce::default()));

struct Reload;

impl ServerReloadListener for Reload {
    fn prepare(
        &self,
        context: &ServerReloadContext,
    ) -> Result<Box<dyn FnOnce() + Send + 'static>, ReloadResourceError> {
        let mut rows = Vec::new();
        for id in context.list() {
            let Some(bytes) = context.read(id) else {
                continue;
            };
            let parsed: BTreeMap<String, serde_json::Value> = match serde_json::from_slice(bytes) {
                Ok(rows) => rows,
                Err(error) => {
                    log::warn!("foundry: armour data {id}: {error}");
                    continue;
                }
            };
            for (key, row) in parsed {
                rows.push((id.to_string(), key, row.to_string()));
            }
        }
        Ok(Box::new(move || {
            let mut registry = ArmourRegistry::shipped();
            for (file, id, row) in rows {
                if let Err(error) = registry.insert_json(&id, &row) {
                    log::warn!("foundry: armour data {file}, item {id}: {error}");
                }
            }
            *DATA.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(registry);
            FALLBACK_LOGGED
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clear();
        }))
    }
}

pub fn add_reload_listener(listeners: &mut dyn ServerReloadListeners) {
    let added = Identifier::parse("foundry_settlements:armour_data")
        .ok()
        .zip(FileToIdConverter::json(FOLDER).ok())
        .is_some_and(|(id, files)| listeners.add_listener(id, files, Arc::new(Reload)).is_ok());
    if !added {
        log::error!("foundry: could not register foundry_settlements:armour_data reload listener");
    }
}

/// Colonists take the per-part armour roll instead of vanilla's one armour value.
pub fn replace_native_armour(event: &mut LivingIncomingDamageEvent<'_>) {
    if event.kind == super::COLONIST {
        event.container.add_reduction_modifier(Reduction::Armor, |_, _| 0.0);
    }
}

pub fn snapshot() -> Arc<ArmourRegistry> {
    Arc::clone(&DATA.read().unwrap_or_else(|e| e.into_inner()))
}

pub fn for_item(item: &str) -> Option<ArmourEntry> {
    snapshot().get_with(item, &super::materials::data())
}

const WORN_SLOTS: [EquipmentSlot; 4] = [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet];

/// The armour a living entity really wears, head first.
pub fn worn_pieces(host: &dyn Host, living: LivingRef) -> Armour {
    WORN_SLOTS
        .into_iter()
        .filter_map(|slot| living.with_equipment(host, slot, |v| v.project()).flatten())
        .filter_map(|stack| resolve_stack(host, &stack))
        .collect()
}

/// Wears the outermost piece over `part`, as vanilla wears armour.
pub fn wear_struck(host: &mut dyn ServerHost, level: LevelRef, living: LivingRef, part: Kind, damage: f32) {
    let covering = WORN_SLOTS.into_iter().find_map(|slot| {
        let stack = living.with_equipment(&*host, slot, |v| v.project()).flatten()?;
        resolve_stack(&*host, &stack)?.coverage.covers_body_part(part).then_some((slot, stack))
    });
    let Some((slot, stack)) = covering else { return };
    // Vanilla's armour rule: a quarter of the damage, at least one point.
    let points = ((damage / 4.0) as i32).max(1);
    match stack.hurt_and_break(host, level, points, None) {
        Ok(left) => {
            if let Err(error) = living.set_equipment(host, slot, left) {
                log::warn!("armour wear not written back: {error:?}");
            }
        }
        Err(error) => log::warn!("armour wear failed: {error:?}"),
    }
}

pub fn resolve_stack(host: &dyn Host, stack: &ItemStack) -> Option<ArmourEntry> {
    let item = stack.item().id(host)?;
    let registry = snapshot();
    let row = registry.get_with(item, &super::materials::data());
    let mut entry = match row {
        Some(entry) => entry,
        None => resolve_stack_with(host, stack, item, &registry)?,
    };
    // An estimate already read the reduced attributes; a data row does not look at the stack.
    if row.is_some() || registry.get(item).is_some() {
        let lost = super::taint::percent(stack, "armour");
        let rating = &mut entry.rating;
        for value in [&mut rating.sharp, &mut rating.blunt, &mut rating.heat] {
            *value = crate::core::taint::reduced(f64::from(*value), lost) as f32;
        }
    }
    Some(entry)
}

fn resolve_stack_with(
    host: &dyn Host,
    stack: &ItemStack,
    item: &str,
    registry: &ArmourRegistry,
) -> Option<ArmourEntry> {
    if let Some(entry) = registry.get(item) {
        return Some(entry);
    }
    let slot = native_item_armour_slot(host, stack, item)?;
    let (points, toughness) = native_item_armour_stats(host, stack, slot)?;
    let entry = estimate_from_points(points, toughness, slot)?;
    log_fallback_once(item, points, toughness);
    Some(entry)
}

fn log_fallback_once(item: &str, points: f32, toughness: f32) {
    if !FALLBACK_LOGGED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .should_log(item)
    {
        return;
    }
    log::info!(
        "foundry: estimating armour ratings for {item} from points={points:.1}, toughness={toughness:.1}"
    );
}

fn parse_slot_name(name: &str) -> Option<Slot> {
    match name {
        "head" => Some(Slot::Head),
        "chest" => Some(Slot::Chest),
        "legs" => Some(Slot::Legs),
        "feet" => Some(Slot::Feet),
        _ => None,
    }
}

fn slot_matches(modifier_slot: Option<&str>, slot: Slot) -> bool {
    match modifier_slot {
        None | Some("any" | "armor") => true,
        Some(other) => parse_slot_name(other) == Some(slot),
    }
}

fn native_item_armour_slot(host: &dyn Host, stack: &ItemStack, item: &str) -> Option<Slot> {
    if let Some(component) = ComponentId::new("minecraft:equippable") {
        if let Some(Tag::Compound(row)) = ItemResource::of(stack).value(host, &component) {
            if let Some(Tag::String(slot_name)) = row.get(&JavaString::from("slot")) {
                if let Some(slot) = parse_slot_name(&slot_name.to_string_lossy()) {
                    return Some(slot);
                }
            }
        }
    }
    Slot::of_armour(item)
}

fn native_item_armour_stats(host: &dyn Host, stack: &ItemStack, slot: Slot) -> Option<(f32, f32)> {
    let component = ComponentId::new("minecraft:attribute_modifiers")?;
    let Tag::List(rows) = ItemResource::of(stack).value(host, &component)? else {
        return None;
    };
    let mut points = 0.0f64;
    let mut toughness = 0.0f64;
    for row in rows {
        let Tag::Compound(row) = row else {
            continue;
        };
        let get = |key: &str| row.get(&JavaString::from(key));
        let text = |key: &str| match get(key) {
            Some(Tag::String(value)) => Some(value.to_string_lossy()),
            _ => None,
        };
        let Some(attribute) = text("type") else {
            continue;
        };
        let attr_short = attribute.strip_prefix("minecraft:").unwrap_or(&attribute);
        if attr_short != "armor" && attr_short != "armor_toughness" {
            continue;
        }
        if !slot_matches(text("slot").as_deref(), slot) {
            continue;
        }
        let amount = match get("amount") {
            Some(Tag::Double(value)) => f64::from_bits(*value),
            Some(Tag::Float(value)) => f32::from_bits(*value) as f64,
            Some(Tag::Int(value)) => *value as f64,
            Some(Tag::Long(value)) => *value as f64,
            _ => continue,
        };
        if !amount.is_finite() {
            continue;
        }
        if text("operation").as_deref() != Some("add_value") {
            continue;
        }
        if attr_short == "armor" {
            points += amount;
        } else {
            toughness += amount;
        }
    }
    (points > 0.0 || toughness > 0.0).then_some((points as f32, toughness as f32))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::garments::Coverage;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;

    fn armour_modifier(attr: &str, amount: f64, slot: &str) -> Tag {
        Tag::Compound(Compound::from([
            (JavaString::from("type"), Tag::String(attr.into())),
            (JavaString::from("id"), Tag::String(format!("example:{attr}").as_str().into())),
            (JavaString::from("amount"), Tag::Double(amount.to_bits())),
            (JavaString::from("operation"), Tag::String("add_value".into())),
            (JavaString::from("slot"), Tag::String(slot.into())),
        ]))
    }

    #[test]
    fn modded_armour_stack_estimates_from_attributes_and_equippable_slot() {
        let mut host = FakeHost::new();
        let id = Identifier::parse("example:mythril_cuirass").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        host.registries.item_component(
            "example:mythril_cuirass",
            "minecraft:equippable",
            Tag::Compound(Compound::from([(
                JavaString::from("slot"),
                Tag::String("chest".into()),
            )])),
        );
        host.registries.item_component(
            "example:mythril_cuirass",
            "minecraft:attribute_modifiers",
            Tag::List(vec![
                armour_modifier("minecraft:armor", 8.0, "chest"),
                armour_modifier("minecraft:armor_toughness", 2.0, "chest"),
            ]),
        );
        let stack = ItemStack::of(host.item_key(&id).unwrap());
        let reg = ArmourRegistry::shipped();
        let entry = resolve_stack_with(&host, &stack, "example:mythril_cuirass", &reg).unwrap();
        assert_eq!(entry.coverage, Coverage::TORSO.or(Coverage::ARMS));
        assert!((entry.rating.sharp - 1.06).abs() < 1e-4);
        assert!((entry.rating.blunt - 0.50).abs() < 1e-4);
        assert!((entry.rating.heat - 0.49).abs() < 1e-4);
    }

    #[test]
    fn datapack_entry_beats_native_attribute_estimate() {
        let mut host = FakeHost::new();
        let id = Identifier::parse("example:mythril_cuirass").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        host.registries.item_component(
            "example:mythril_cuirass",
            "minecraft:equippable",
            Tag::Compound(Compound::from([(
                JavaString::from("slot"),
                Tag::String("chest".into()),
            )])),
        );
        host.registries.item_component(
            "example:mythril_cuirass",
            "minecraft:attribute_modifiers",
            Tag::List(vec![armour_modifier("minecraft:armor", 8.0, "chest")]),
        );
        let stack = ItemStack::of(host.item_key(&id).unwrap());
        let mut reg = ArmourRegistry::shipped();
        reg.insert_json(
            "example:mythril_cuirass",
            r#"{"sharp":1.40,"blunt":0.80,"heat":0.60,"coverage":["torso"]}"#,
        )
        .unwrap();
        let entry = resolve_stack_with(&host, &stack, "example:mythril_cuirass", &reg).unwrap();
        assert_eq!(entry.coverage, Coverage::TORSO);
        assert_eq!(entry.rating.sharp, 1.40);
        assert_eq!(entry.rating.blunt, 0.80);
        assert_eq!(entry.rating.heat, 0.60);
    }

    #[test]
    fn non_armour_stack_returns_none() {
        let mut host = FakeHost::new();
        let id = Identifier::parse("example:wooden_stick").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        let stack = ItemStack::of(host.item_key(&id).unwrap());
        let reg = ArmourRegistry::shipped();
        assert!(resolve_stack_with(&host, &stack, "example:wooden_stick", &reg).is_none());
    }
}
