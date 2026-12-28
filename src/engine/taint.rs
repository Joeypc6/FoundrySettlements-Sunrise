//! #350: marks a stack taken off a body and writes its penalties into its own components.

use super::lang;
use crate::core::quality_stack::TAINTED_COMPONENT;
use crate::core::taint::{self, Kinds, Penalties};
use crate::line;
use mod_api::text::TextStyle;
use mod_api::*;
use std::sync::Arc;

const ATTRIBUTES: &str = "minecraft:attribute_modifiers";
const MAX_DAMAGE: &str = "minecraft:max_damage";
const DAMAGE: &str = "minecraft:damage";
const SPEED_ID: &str = "foundry_settlements:tainted_speed";
const COLOUR: &str = "#a07070";

fn key(name: &str) -> JavaString {
    JavaString::from(name)
}

/// What `stack` counts as: its name, else what the armour and weapon data say of it.
pub fn kinds(host: &dyn Host, stack: &ItemStack) -> Kinds {
    let Some(id) = stack.item().id(host) else {
        return Kinds::default();
    };
    let mut kinds = taint::kinds(id);
    kinds.armour |= super::armour_data::resolve_stack(host, stack).is_some();
    kinds.weapon |= super::weapon_stats::registered_melee_rank(host, stack).is_some() || super::weapon_profiles::is_bow(id);
    kinds.weapon |= shoots(stack.use_animation(host), |tag| {
        Identifier::parse(tag)
            .ok()
            .and_then(|id| host.tags().key(&id))
            .is_some_and(|key| host.tags().is_in_tag(stack.item(), key.typed::<ItemKey>()) == Some(true))
    });
    kinds
}

/// A bow or crossbow by what using it does or by the mod's weapon tags, whatever it is called.
fn shoots(animation: UseAnimation, in_tag: impl Fn(&str) -> bool) -> bool {
    matches!(animation, UseAnimation::Bow | UseAnimation::Crossbow)
        || in_tag(crate::core::ranged::WEAPONS)
        || in_tag(crate::core::ranged::CROSSBOWS)
}

fn data(res: &ItemResource) -> Option<Compound> {
    match res.component(&ComponentId::new(TAINTED_COMPONENT)?)? {
        Tag::Compound(map) => Some(map),
        _ => None,
    }
}

/// A percentage stored on a tainted stack; 0 on a clean one.
pub fn percent(stack: &ItemStack, name: &str) -> i32 {
    match data(&ItemResource::of(stack)).and_then(|d| d.get(&key(name)).cloned()) {
        Some(Tag::Int(v)) => v,
        _ => 0,
    }
}

fn set(host: &dyn Host, stack: ItemStack, id: &str, value: Tag) -> ItemStack {
    let Some(id) = ComponentId::new(id) else {
        return stack;
    };
    let changed = ItemResource::of(&stack)
        .with_component(host, &id, value)
        .ok()
        .and_then(|r| r.to_stack(stack.count()));
    changed.unwrap_or_else(|| {
        log::warn!("foundry: tainted stack refused {id:?}");
        stack
    })
}

fn int(host: &dyn Host, stack: &ItemStack, id: &str) -> Option<i32> {
    match ItemResource::of(stack).value(host, &ComponentId::new(id)?)? {
        Tag::Int(v) => Some(v),
        _ => None,
    }
}

/// The attribute rows of a tainted piece: less armour, less attack damage, slower digging.
pub fn penalised_rows(rows: Vec<Tag>, kinds: Kinds, p: Penalties) -> Vec<Tag> {
    let mut base_damage_taken = false;
    let mut out: Vec<Tag> = rows
        .into_iter()
        .map(|row| {
            let Tag::Compound(mut row) = row else {
                return row;
            };
            let text = |name: &str| match row.get(&key(name)) {
                Some(Tag::String(s)) => s.to_string_lossy(),
                _ => String::new(),
            };
            let attribute = text("type");
            let attribute = attribute.strip_prefix("minecraft:").unwrap_or(&attribute);
            let added = text("operation") == "add_value";
            let Some(Tag::Double(bits)) = row.get(&key("amount")) else {
                return Tag::Compound(row);
            };
            let amount = f64::from_bits(*bits);
            let new = match attribute {
                "armor" | "armor_toughness" if kinds.armour => taint::reduced(amount, p.armour),
                "attack_damage" if kinds.weapon && added && !base_damage_taken => {
                    base_damage_taken = true;
                    taint::reduced_attack(amount, p.weapon_damage)
                }
                "attack_damage" if kinds.weapon => taint::reduced(amount, p.weapon_damage),
                _ => amount,
            };
            row.insert(key("amount"), Tag::Double(new.to_bits()));
            Tag::Compound(row)
        })
        .collect();
    if kinds.tool && p.tool_speed > 0 {
        out.push(Tag::Compound(Compound::from([
            (
                key("type"),
                Tag::String("minecraft:block_break_speed".into()),
            ),
            (key("id"), Tag::String(SPEED_ID.into())),
            (
                key("amount"),
                Tag::Double((-f64::from(p.tool_speed.min(100)) / 100.0).to_bits()),
            ),
            (key("operation"), Tag::String("add_multiplied_total".into())),
            (key("slot"), Tag::String("mainhand".into())),
        ])));
    }
    out
}

/// `stack` as taken off `owner`'s body. Blocks, materials and food come back unchanged, as does a
/// piece already tainted (the penalties never stack).
pub fn apply(host: &dyn Host, mut stack: ItemStack, owner: &str, p: Penalties) -> ItemStack {
    let kinds = kinds(host, &stack);
    if !kinds.any() || super::stack_quality::resource_tainted(&ItemResource::of(&stack)) {
        return stack;
    }
    let rows =
        ComponentId::new(ATTRIBUTES).and_then(|id| ItemResource::of(&stack).value(host, &id));
    if let Some(Tag::List(rows)) = rows {
        stack = set(
            host,
            stack,
            ATTRIBUTES,
            Tag::List(penalised_rows(rows, kinds, p)),
        );
    }
    if kinds.tool {
        if let Some(max) = int(host, &stack, MAX_DAMAGE) {
            let (max, damage) =
                taint::worn_faster(max, int(host, &stack, DAMAGE).unwrap_or(0), p.tool_wear);
            stack = set(host, stack, MAX_DAMAGE, Tag::Int(max));
            stack = set(host, stack, DAMAGE, Tag::Int(damage));
        }
    }
    let mut style = TextStyle::default();
    style.color = Some(COLOUR.into());
    let name = stack.custom_name(host).ok().flatten().unwrap_or_else(|| {
        let id = stack.item().id(host).unwrap_or_default();
        Text::literal(format!(
            "tainted {}",
            id.rsplit(':').next().unwrap_or(id).replace('_', " ")
        ))
    });
    let _ = stack.set_custom_name(host, Some(&name.with_style(style)));
    set(host, stack, TAINTED_COMPONENT, Tag::Compound(record(kinds, owner, p)))
}

/// What a tainted stack remembers: whose body, and the penalties its attributes cannot carry.
fn record(kinds: Kinds, owner: &str, p: Penalties) -> Compound {
    let mut map = Compound::from([(key("from"), Tag::String(key(owner)))]);
    if kinds.armour {
        map.insert(key("armour"), Tag::Int(p.armour));
    }
    if kinds.tool {
        map.insert(key("speed"), Tag::Int(p.tool_speed));
    }
    if kinds.weapon {
        map.insert(key("damage"), Tag::Int(p.weapon_damage));
    }
    map
}

/// Arrows, bolts and thrown tridents record their weapon: a tainted one hits for less.
pub fn incoming(event: &mut LivingIncomingDamageEvent<'_>) {
    let Some(weapon) = event.weapon.as_ref().and_then(|w| w.project()) else {
        return;
    };
    let lost = percent(&weapon, "damage");
    let damage = event.container.new_damage();
    let Some(cut) = taint::projectile_hit(damage, event.source.causing, event.source.direct, lost) else {
        return;
    };
    if let Err(error) = event.container.set_new_damage(cut) {
        log::warn!("foundry: tainted projectile damage refused: {error:?}");
    }
}

/// A weapon stack's saved form without enchantments, for an arrow that records it only to carry the taint.
pub fn bare_weapon(mut weapon: Compound) -> Compound {
    if let Some(Tag::Compound(components)) = weapon.get(&key("components")) {
        let mut components = components.clone();
        components.remove(&key("minecraft:enchantments"));
        weapon.insert(key("components"), Tag::Compound(components));
    }
    weapon
}

struct TaintTooltip;

impl TooltipAppender for TaintTooltip {
    fn append(
        &self,
        _host: &dyn ClientHost,
        stack: &ItemStack,
        _context: &TooltipAppendContext,
        lines: &mut Vec<(Text, u32)>,
    ) {
        let Some(Tag::String(from)) =
            data(&ItemResource::of(stack)).and_then(|d| d.get(&key("from")).cloned())
        else {
            return;
        };
        let mut style = TextStyle::default();
        style.color = Some(COLOUR.into());
        let line = line!(
            "tooltip.foundry_settlements.tainted_from",
            "Tainted: taken from %s's body",
            from.to_string_lossy()
        );
        lines.push((lang::text(&line).with_style(style), u32::MAX));
    }
}

pub fn register(r: &mut dyn Registrar) {
    r.register_tooltip_appender(
        TAINTED_COMPONENT,
        TooltipPlacement::AfterAll,
        Arc::new(TaintTooltip),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(attribute: &str, amount: f64) -> Tag {
        Tag::Compound(Compound::from([
            (key("type"), Tag::String(attribute.into())),
            (key("amount"), Tag::Double(amount.to_bits())),
            (key("operation"), Tag::String("add_value".into())),
        ]))
    }

    fn amounts(rows: &[Tag]) -> Vec<f64> {
        rows.iter()
            .filter_map(|r| match r {
                Tag::Compound(m) => match m.get(&key("amount")) {
                    Some(Tag::Double(b)) => Some(f64::from_bits(*b)),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_bow_is_a_weapon_by_its_use_or_its_tag() {
        let untagged = |_: &str| false;
        assert!(shoots(UseAnimation::Bow, untagged));
        assert!(shoots(UseAnimation::Crossbow, untagged));
        assert!(shoots(UseAnimation::None, |tag| tag == crate::core::ranged::WEAPONS));
        assert!(shoots(UseAnimation::None, |tag| tag == crate::core::ranged::CROSSBOWS));
        assert!(!shoots(UseAnimation::Eat, untagged));
        assert!(!shoots(UseAnimation::None, untagged));
    }

    #[test]
    fn only_weapons_record_the_damage_penalty() {
        let p = Penalties { armour: 25, tool_speed: 20, tool_wear: 50, weapon_damage: 15 };
        let bow = record(Kinds { weapon: true, ..Kinds::default() }, "Ada", p);
        assert_eq!(bow.get(&key("damage")), Some(&Tag::Int(15)));
        let pick = record(Kinds { tool: true, ..Kinds::default() }, "Ada", p);
        assert_eq!(pick.get(&key("damage")), None);
    }

    #[test]
    fn a_bare_weapon_keeps_the_taint_and_drops_the_enchantments() {
        let components = Compound::from([
            (key("minecraft:enchantments"), Tag::Compound(Compound::new())),
            (key(TAINTED_COMPONENT), Tag::Compound(Compound::new())),
        ]);
        let weapon = Compound::from([
            (key("id"), Tag::String("minecraft:bow".into())),
            (key("components"), Tag::Compound(components)),
        ]);
        let bare = bare_weapon(weapon);
        let Some(Tag::Compound(left)) = bare.get(&key("components")) else {
            panic!("no components")
        };
        assert!(left.get(&key("minecraft:enchantments")).is_none());
        assert!(left.get(&key(TAINTED_COMPONENT)).is_some());
    }

    #[test]
    fn rows_lose_armour_damage_and_digging_speed() {
        let p = Penalties {
            armour: 25,
            tool_speed: 20,
            tool_wear: 50,
            weapon_damage: 15,
        };
        let armour = Kinds {
            armour: true,
            ..Kinds::default()
        };
        assert_eq!(
            amounts(&penalised_rows(
                vec![
                    row("minecraft:armor", 8.0),
                    row("minecraft:armor_toughness", 2.0)
                ],
                armour,
                p
            )),
            [6.0, 1.5]
        );
        let axe = Kinds {
            tool: true,
            weapon: true,
            armour: false,
        };
        let out = amounts(&penalised_rows(
            vec![row("minecraft:attack_damage", 8.0)],
            axe,
            p,
        ));
        assert!((out[0] - 6.65).abs() < 1e-9 && out[1] == -0.2, "{out:?}");
    }
}
