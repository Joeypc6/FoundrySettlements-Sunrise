//! #350: what "taken from a body" costs a piece of equipment.

use super::Slot;
use super::rules::Rules;

/// The penalties as percentages, fixed on a stack when it is tainted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Penalties {
    pub armour: i32,
    pub tool_speed: i32,
    pub tool_wear: i32,
    pub weapon_damage: i32,
}

impl Penalties {
    pub fn of(rules: &Rules) -> Self {
        Penalties {
            armour: rules.taint_armour_percent,
            tool_speed: rules.taint_tool_speed_percent,
            tool_wear: rules.taint_tool_wear_percent,
            weapon_damage: rules.taint_weapon_damage_percent,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Kinds {
    pub armour: bool,
    pub tool: bool,
    pub weapon: bool,
}

impl Kinds {
    pub fn any(self) -> bool {
        self.armour || self.tool || self.weapon
    }
}

const TOOLS: [&str; 6] = ["pickaxe", "axe", "shovel", "hoe", "shears", "fishing_rod"];
const WEAPONS: [&str; 8] = [
    "sword", "axe", "bow", "crossbow", "greatbow", "trident", "mace", "spear",
];

/// What `item` counts as, by its name; blocks, materials and food are none of these.
pub fn kinds(item: &str) -> Kinds {
    let path = super::short(item);
    let is = |names: &[&str]| {
        names
            .iter()
            .any(|n| path == *n || path.strip_suffix(n).is_some_and(|p| p.ends_with('_')))
    };
    Kinds {
        armour: Slot::of_armour(item).is_some_and(|_| {
            !path.ends_with("pumpkin") && !path.ends_with("_head") && !path.ends_with("_skull")
        }) || path == "shield",
        tool: is(&TOOLS),
        weapon: is(&WEAPONS),
    }
}

/// `value` less `percent`.
pub fn reduced(value: f64, percent: i32) -> f64 {
    value * (1.0 - f64::from(percent.clamp(0, 100)) / 100.0)
}

/// The damage of a projectile hit after its weapon's taint; melee already lost it on the stack's attributes.
pub fn projectile_hit(damage: f32, causing: i32, direct: i32, percent: i32) -> Option<f32> {
    (direct != 0 && direct != causing && percent > 0).then(|| reduced(f64::from(damage), percent) as f32)
}

/// An added attack damage so that the total, the player's base 1 included, drops by `percent`.
pub fn reduced_attack(added: f64, percent: i32) -> f64 {
    reduced(added + 1.0, percent) - 1.0
}

/// New `(max_damage, damage)` for `percent` more durability loss: the same share used, fewer uses.
pub fn worn_faster(max: i32, damage: i32, percent: i32) -> (i32, i32) {
    if max <= 0 {
        return (max, damage);
    }
    let new_max =
        ((f64::from(max) / (1.0 + f64::from(percent.max(0)) / 100.0)).round() as i32).max(1);
    let new_damage = (f64::from(damage) * f64::from(new_max) / f64::from(max)).round() as i32;
    (new_max, new_damage.clamp(0, new_max - 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_equipment_and_tools_taint() {
        for item in [
            "minecraft:iron_chestplate",
            "minecraft:shield",
            "minecraft:iron_sword",
            "minecraft:bow",
            "foundry_settlements:greatbow",
            "minecraft:stone_pickaxe",
            "minecraft:shears",
        ] {
            assert!(kinds(item).any(), "{item}");
        }
        for item in [
            "minecraft:stone",
            "minecraft:carved_pumpkin",
            "minecraft:zombie_head",
            "minecraft:bread",
            "minecraft:iron_ingot",
            "minecraft:bowl",
        ] {
            assert!(!kinds(item).any(), "{item}");
        }
        let axe = kinds("minecraft:iron_axe");
        assert!(axe.tool && axe.weapon && !kinds("minecraft:iron_pickaxe").weapon);
    }

    #[test]
    fn a_tainted_projectile_loses_damage_and_melee_is_not_cut_twice() {
        let cut = projectile_hit(6.0, 7, 12, 15).unwrap();
        assert!((cut - 5.1).abs() < 1e-5, "{cut}");
        assert_eq!(projectile_hit(6.0, 7, 7, 15), None, "melee");
        assert_eq!(projectile_hit(6.0, 7, 0, 15), None, "no direct entity");
        assert_eq!(projectile_hit(6.0, 7, 12, 0), None, "clean weapon");
    }

    #[test]
    fn each_penalty_applies() {
        assert_eq!(reduced(8.0, 25), 6.0);
        assert!((reduced_attack(5.0, 15) + 1.0 - 6.0 * 0.85).abs() < 1e-9);
        assert_eq!(worn_faster(1500, 300, 50), (1000, 200));
        assert_eq!(worn_faster(59, 58, 50), (39, 38));
    }
}
