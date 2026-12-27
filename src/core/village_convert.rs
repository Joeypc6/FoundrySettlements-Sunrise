//! VILLAGES V3: pure villager/trader conversion helpers (profession mapping, stable naming, lightning protection).

use super::Work;
use super::strays::StrayKind;
use super::village_rules;

pub const COLONIST: &str = "foundry_settlements:colonist";
pub const WITCH: &str = "minecraft:witch";
pub const ZOMBIE_VILLAGER: &str = "minecraft:zombie_villager";

const NAMES: [&str; 24] = [
    "Aldric", "Brenna", "Corwin", "Dara", "Edric", "Fenna", "Garrick", "Hilda", "Ivor", "Jora", "Kestrel", "Lyra", "Marek", "Nessa", "Osric", "Petra", "Quill", "Rowan", "Sable", "Tobias", "Una", "Varek", "Wren", "Yara",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub name: String,
    pub what: StrayKind,
}

fn mix(uuid: u128, salt: u64) -> u64 {
    let mut z = (uuid as u64) ^ ((uuid >> 64) as u64).rotate_left(31) ^ salt;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The name a player gave, without the spaces around it; `None` for none or a blank one.
pub fn given_name(custom_name: Option<&str>) -> Option<&str> {
    custom_name.map(str::trim).filter(|s| !s.is_empty())
}

pub fn pick_name(old_uuid: u128, custom_name: Option<&str>) -> String {
    if let Some(name) = given_name(custom_name) {
        return name.to_owned();
    }
    NAMES[(mix(old_uuid, 0x9E37_79B9_7F4A_7C15) as usize) % NAMES.len()].to_owned()
}

pub fn skill_for_profession(profession: Option<&str>, old_uuid: u128) -> Work {
    let key = profession.map(|p| p.strip_prefix("minecraft:").unwrap_or(p));
    match key {
        Some("farmer") => Work::Farm,
        Some("fisherman") => Work::Fish,
        Some("shepherd") => Work::Ranch,
        Some("fletcher") => Work::Hunt,
        Some("librarian" | "cartographer") => Work::Research,
        Some("cleric") => Work::Doctor,
        Some("armorer" | "toolsmith" | "weaponsmith") => Work::Smith,
        Some("butcher") => Work::Cook,
        Some("leatherworker") => Work::Tailor,
        Some("mason") => Work::Art,
        _ => Work::ALL[(mix(old_uuid, 0xBF58_476D_1CE4_E5B9) as usize) % Work::ALL.len()],
    }
}

pub fn skill_level(villager_level: Option<u32>) -> u32 {
    villager_level.unwrap_or(1).clamp(1, 5) * 2
}

pub fn plan(kind: &str, old_uuid: u128, custom_name: Option<&str>, profession: Option<&str>, villager_level: Option<u32>) -> Option<Plan> {
    let what = if kind == village_rules::TRADER {
        StrayKind::Trader
    } else if kind == village_rules::VILLAGER {
        StrayKind::Settler {
            skill: skill_for_profession(profession, old_uuid),
            level: skill_level(villager_level),
        }
    } else {
        return None;
    };
    Some(Plan { name: pick_name(old_uuid, custom_name), what })
}

pub fn cancel_conversion(kind: &str, outcome: &str) -> bool {
    kind == COLONIST && matches!(outcome, WITCH | ZOMBIE_VILLAGER)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_fifteen_professions_map_to_their_spec_skills() {
        let fixed = [
            ("minecraft:farmer", Work::Farm),
            ("minecraft:fisherman", Work::Fish),
            ("minecraft:shepherd", Work::Ranch),
            ("minecraft:fletcher", Work::Hunt),
            ("minecraft:librarian", Work::Research),
            ("minecraft:cartographer", Work::Research),
            ("minecraft:cleric", Work::Doctor),
            ("minecraft:armorer", Work::Smith),
            ("minecraft:toolsmith", Work::Smith),
            ("minecraft:weaponsmith", Work::Smith),
            ("minecraft:butcher", Work::Cook),
            ("minecraft:leatherworker", Work::Tailor),
            ("minecraft:mason", Work::Art),
        ];
        for (prof, want) in fixed {
            assert_eq!(skill_for_profession(Some(prof), 42), want, "{prof}");
            let bare = prof.strip_prefix("minecraft:").unwrap();
            assert_eq!(skill_for_profession(Some(bare), 42), want, "{bare}");
        }
        let uuid = 0x1234_5678_9abc_def0_0fed_cba9_8765_4321;
        let none_a = skill_for_profession(Some("minecraft:none"), uuid);
        let none_b = skill_for_profession(Some("minecraft:none"), uuid);
        let nitwit = skill_for_profession(Some("minecraft:nitwit"), uuid);
        let missing = skill_for_profession(None, uuid);
        assert_eq!(none_a, none_b);
        assert_eq!(none_a, nitwit);
        assert_eq!(none_a, missing);
        let distinct: std::collections::BTreeSet<Work> = (0u128..64).map(|u| skill_for_profession(Some("minecraft:none"), u)).collect();
        assert!(distinct.len() >= 10, "UUID fallback spreads across skills: {}", distinct.len());
    }

    #[test]
    fn skill_level_doubles_villager_level_within_two_to_ten() {
        assert_eq!(skill_level(None), 2);
        assert_eq!(skill_level(Some(0)), 2);
        assert_eq!(skill_level(Some(1)), 2);
        assert_eq!(skill_level(Some(2)), 4);
        assert_eq!(skill_level(Some(3)), 6);
        assert_eq!(skill_level(Some(4)), 8);
        assert_eq!(skill_level(Some(5)), 10);
        assert_eq!(skill_level(Some(99)), 10);
    }

    #[test]
    fn name_keeps_custom_name_or_picks_stable_foundry_name_per_uuid() {
        assert_eq!(pick_name(1, Some("Bob")), "Bob");
        assert_eq!(pick_name(1, Some("  Bob  ")), "Bob");
        assert_eq!((given_name(Some(" Bob ")), given_name(Some("  ")), given_name(None)), (Some("Bob"), None, None));
        let a = pick_name(0xABCD_1234, None);
        let b = pick_name(0xABCD_1234, Some("   "));
        assert_eq!(a, b);
        assert!(NAMES.contains(&a.as_str()));
        let distinct: std::collections::BTreeSet<String> = (0u128..64).map(|u| pick_name(u, None)).collect();
        assert!(distinct.len() >= 10, "UUID names spread across table: {}", distinct.len());
    }

    #[test]
    fn plan_builds_settler_for_villager_trader_for_wandering_trader_and_none_for_others() {
        let settler = plan(village_rules::VILLAGER, 7, Some("Bob"), Some("minecraft:librarian"), Some(3)).unwrap();
        assert_eq!(settler, Plan { name: "Bob".into(), what: StrayKind::Settler { skill: Work::Research, level: 6 } });

        let trader = plan(village_rules::TRADER, 9, None, None, None).unwrap();
        assert_eq!(trader.what, StrayKind::Trader);
        assert_eq!(trader.name, pick_name(9, None));

        assert_eq!(plan(COLONIST, 7, None, Some("minecraft:farmer"), Some(2)), None);
        assert_eq!(plan("minecraft:zombie_villager", 7, None, Some("minecraft:farmer"), Some(2)), None);
    }

    #[test]
    fn lightning_and_zombie_conversions_are_cancelled_only_for_colonists() {
        assert!(cancel_conversion(COLONIST, WITCH));
        assert!(cancel_conversion(COLONIST, ZOMBIE_VILLAGER));
        assert!(!cancel_conversion(village_rules::VILLAGER, WITCH));
        assert!(!cancel_conversion(village_rules::VILLAGER, ZOMBIE_VILLAGER));
        assert!(!cancel_conversion("minecraft:pig", "minecraft:zombified_piglin"));
    }
}
