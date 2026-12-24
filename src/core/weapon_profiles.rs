use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

pub const NATIVE_DAMAGE_SCALE: f64 = 23.0 / 6.0;

/// Vanilla weapon rows are `native` and have no numbers, so fallbacks use Foundry's longsword, mace, and spear rows.
const FALLBACK_REFERENCE_ROWS: &[(GuessedWeaponType, &str)] = &[
    (GuessedWeaponType::Cut, "foundry_settlements:longsword"),
    (GuessedWeaponType::Blunt, "foundry_settlements:mace"),
    (GuessedWeaponType::Stab, "foundry_settlements:spear"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuessedWeaponType {
    Cut,
    Blunt,
    Stab,
}

pub const MELEE_WEAPON_TAGS: &[(&str, GuessedWeaponType)] = &[
    ("minecraft:swords", GuessedWeaponType::Cut),
    ("minecraft:axes", GuessedWeaponType::Cut),
    ("minecraft:spears", GuessedWeaponType::Stab),
    ("c:tools/mace", GuessedWeaponType::Blunt),
    ("c:tools/trident", GuessedWeaponType::Stab),
];

impl GuessedWeaponType {
    pub fn damage_type(self) -> &'static str {
        match self {
            Self::Cut => "foundry_settlements:cut",
            Self::Blunt => "foundry_settlements:blunt",
            Self::Stab => "foundry_settlements:stab",
        }
    }

    /// Reference rows keep researched non-damage values; item damage is converted by 23/6 and penetration grows with it.
    pub fn reference_item(self) -> &'static str {
        FALLBACK_REFERENCE_ROWS
            .iter()
            .find_map(|(kind, item)| (*kind == self).then_some(*item))
            .expect("every melee weapon type has a fallback reference")
    }
}

pub fn guess_weapon_type(tags: &[&str]) -> Option<GuessedWeaponType> {
    for (wanted, kind) in MELEE_WEAPON_TAGS {
        if tags.contains(wanted) {
            return Some(*kind);
        }
    }
    None
}

pub fn fallback_profile(
    kind: GuessedWeaponType,
    native_damage: f64,
    reference: &Profile,
) -> Option<Profile> {
    let damage = native_damage * NATIVE_DAMAGE_SCALE;
    if !damage.is_finite() || damage <= 0.0 || reference.damage_type != kind.damage_type() {
        return None;
    }
    let ratio = if reference.damage > 0.0 { damage / reference.damage } else { 1.0 };
    Some(Profile {
        damage,
        penetration: (reference.penetration * ratio).min(1.0),
        ..reference.clone()
    })
}

#[derive(Default)]
pub struct FallbackLogOnce(BTreeSet<String>);

impl FallbackLogOnce {
    pub fn should_log(&mut self, item: &str) -> bool {
        self.0.insert(item.to_owned())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NativeOrFixed<T> {
    Fixed(T),
    Native,
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for NativeOrFixed<T> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "lowercase")]
        enum Sentinel {
            Native,
        }
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Value<T> {
            Fixed(T),
            Sentinel(Sentinel),
        }
        Ok(match Value::deserialize(deserializer)? {
            Value::Fixed(value) => Self::Fixed(value),
            Value::Sentinel(Sentinel::Native) => Self::Native,
        })
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct AccuracyPoint {
    pub distance: f64,
    pub chance: f64,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub damage: f64,
    pub damage_type: String,
    pub penetration: f64,
    pub cooldown_ticks: u64,
    #[serde(default)]
    pub warmup_ticks: Option<u16>,
    pub range: f64,
    pub accuracy: Vec<AccuracyPoint>,
    #[serde(default)]
    pub recipe_pattern: Option<Vec<String>>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RawProfile {
    pub damage: NativeOrFixed<f64>,
    pub damage_type: String,
    /// The type of one blow in three, for a weapon with a second way to strike.
    #[serde(default)]
    pub second_damage_type: Option<String>,
    pub penetration: NativeOrFixed<f64>,
    pub cooldown_ticks: NativeOrFixed<u64>,
    #[serde(default)]
    pub warmup_ticks: Option<u16>,
    pub range: NativeOrFixed<f64>,
    pub accuracy: NativeOrFixed<Vec<AccuracyPoint>>,
    #[serde(default)]
    pub recipe_pattern: Option<Vec<String>>,
    /// The weapon's name by locale, with `%s` for the material's word.
    #[serde(default)]
    pub names: BTreeMap<String, String>,
}

impl RawProfile {
    /// The damage type of the blow that rolled `roll`.
    pub fn blow_type(&self, roll: u64) -> &str {
        match &self.second_damage_type {
            Some(second) if roll % 3 == 2 => second,
            _ => &self.damage_type,
        }
    }

    fn fixed_profile(&self) -> Option<Profile> {
        let (
            NativeOrFixed::Fixed(damage),
            NativeOrFixed::Fixed(penetration),
            NativeOrFixed::Fixed(cooldown_ticks),
            NativeOrFixed::Fixed(range),
            NativeOrFixed::Fixed(accuracy),
        ) = (
            &self.damage,
            &self.penetration,
            &self.cooldown_ticks,
            &self.range,
            &self.accuracy,
        )
        else {
            return None;
        };
        Some(Profile {
            damage: *damage,
            damage_type: self.damage_type.clone(),
            penetration: *penetration,
            cooldown_ticks: *cooldown_ticks,
            warmup_ticks: self.warmup_ticks,
            range: *range,
            accuracy: accuracy.clone(),
            recipe_pattern: self.recipe_pattern.clone(),
        })
    }
}

struct StoredProfile {
    raw: RawProfile,
    fixed: Option<Profile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    #[serde(default)]
    item: Option<String>,
    #[serde(default)]
    entity: Option<String>,
    profile: String,
}

impl Binding {
    fn target(&self) -> Option<(bool, &str)> {
        match (&self.item, &self.entity) {
            (Some(item), None) => Some((false, item)),
            (None, Some(entity)) => Some((true, entity)),
            _ => None,
        }
    }

    fn describe(&self) -> String {
        let target = self
            .item
            .as_deref()
            .or(self.entity.as_deref())
            .unwrap_or("?");
        format!("invalid weapon binding: {target} -> {}", self.profile)
    }

    fn well_formed(&self) -> bool {
        self.target().is_some_and(|(_, id)| valid_id(id)) && valid_id(&self.profile)
    }
}

fn check_rows(rows: &[Binding], known: impl Fn(&str) -> bool) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for row in rows {
        let Some(key) = row.target() else {
            return Err(row.describe());
        };
        if !row.well_formed() || !known(&row.profile) || !seen.insert(key) {
            return Err(row.describe());
        }
    }
    Ok(())
}

#[derive(Default)]
pub struct Bindings {
    items: BTreeMap<String, String>,
    entities: BTreeMap<String, String>,
}

impl Bindings {
    pub fn profile_for_item(&self, item: &str) -> Option<&str> {
        self.items.get(item).map(String::as_str)
    }

    pub fn profile_for_entity(&self, entity: &str) -> Option<&str> {
        self.entities.get(entity).map(String::as_str)
    }

    pub fn items(&self) -> impl Iterator<Item = &str> {
        self.items.keys().map(String::as_str)
    }

    pub fn insert_json(&mut self, json: &str) -> Result<(), String> {
        let rows: Vec<Binding> = serde_json::from_str(json).map_err(|e| e.to_string())?;
        check_rows(&rows, |_| true)?;
        for row in rows {
            match (row.item, row.entity) {
                (Some(item), _) => self.items.insert(item, row.profile),
                (_, Some(entity)) => self.entities.insert(entity, row.profile),
                _ => None,
            };
        }
        Ok(())
    }
}

/// The bow row an item shoots with: its bound profile, when that profile has a draw time.
pub fn bow_profile<'a>(item: &str, profiles: &'a Registry, bindings: &Bindings) -> Option<&'a Profile> {
    profiles.get(bindings.profile_for_item(item)?).filter(|p| p.warmup_ticks.is_some())
}

/// Every item bound to a bow row, strongest first.
pub fn bows(profiles: &Registry, bindings: &Bindings) -> Vec<String> {
    let mut found: Vec<(&str, f64)> = bindings.items().filter_map(|item| bow_profile(item, profiles, bindings).map(|p| (item, p.damage))).collect();
    found.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    found.into_iter().map(|(item, _)| item.to_owned()).collect()
}

#[derive(Default)]
pub struct Registry {
    profiles: BTreeMap<String, StoredProfile>,
    bindings: BTreeMap<String, String>,
    entity_bindings: BTreeMap<String, String>,
}

impl Registry {
    pub fn get(&self, id: &str) -> Option<&Profile> {
        self.profiles.get(id)?.fixed.as_ref()
    }

    pub fn raw_profile(&self, id: &str) -> Option<&RawProfile> {
        self.profiles.get(id).map(|entry| &entry.raw)
    }

    pub fn raw_profile_for_item(&self, item: &str) -> Option<&RawProfile> {
        self.bindings.get(item).and_then(|id| self.raw_profile(id))
    }

    pub fn raw_profile_for_entity(&self, entity: &str) -> Option<&RawProfile> {
        self.entity_bindings
            .get(entity)
            .and_then(|id| self.raw_profile(id))
    }

    pub fn for_entity(&self, entity: &str) -> Option<&Profile> {
        self.entity_bindings.get(entity).and_then(|id| self.get(id))
    }

    pub fn for_item(&self, item: &str) -> Option<&Profile> {
        self.bindings.get(item).and_then(|id| self.get(id))
    }

    pub fn bind(&mut self, item: &str, profile: &str) -> Result<(), String> {
        if !valid_id(item) || !valid_id(profile) || !self.profiles.contains_key(profile) {
            return Err(format!("invalid weapon binding: {item} -> {profile}"));
        }
        self.bindings.insert(item.to_owned(), profile.to_owned());
        Ok(())
    }

    pub fn insert_bindings_json(&mut self, json: &str) -> Result<(), String> {
        let rows: Vec<Binding> = serde_json::from_str(json).map_err(|e| e.to_string())?;
        check_rows(&rows, |profile| self.profiles.contains_key(profile))?;
        for row in rows {
            match (row.item, row.entity) {
                (Some(item), _) => self.bindings.insert(item, row.profile),
                (_, Some(entity)) => self.entity_bindings.insert(entity, row.profile),
                _ => None,
            };
        }
        Ok(())
    }

    pub fn insert_json(
        &mut self,
        id: &str,
        json: &str,
        damage_exists: impl Fn(&str) -> bool,
    ) -> Result<(), String> {
        if !valid_id(id) {
            return Err(format!("invalid weapon profile id: {id}"));
        }
        let profile: RawProfile = serde_json::from_str(json).map_err(|e| e.to_string())?;
        for kind in [Some(&profile.damage_type), profile.second_damage_type.as_ref()].into_iter().flatten() {
            if !valid_id(kind) || !damage_exists(kind) {
                return Err(format!("unknown damage type {kind}: {id}"));
            }
        }
        if let Some(name) = profile.names.values().find(|name| name.matches("%s").count() != 1) {
            return Err(format!("a weapon name needs one %s for the material: {name}: {id}"));
        }
        if matches!(profile.damage, NativeOrFixed::Fixed(value) if !value.is_finite() || value <= 0.0)
            || matches!(profile.penetration, NativeOrFixed::Fixed(value) if !value.is_finite() || !(0.0..=1.0).contains(&value))
            || matches!(profile.cooldown_ticks, NativeOrFixed::Fixed(0))
            || profile.warmup_ticks == Some(0)
            || matches!(profile.range, NativeOrFixed::Fixed(value) if !value.is_finite() || value <= 0.0)
        {
            return Err(format!("invalid weapon profile: {id}"));
        }
        let mut previous = None;
        for point in match &profile.accuracy {
            NativeOrFixed::Fixed(points) => points.as_slice(),
            NativeOrFixed::Native => &[],
        } {
            if !point.distance.is_finite()
                || point.distance < 0.0
                || previous.is_some_and(|distance| point.distance <= distance)
                || !point.chance.is_finite()
                || !(0.0..=1.0).contains(&point.chance)
            {
                return Err(format!("invalid accuracy curve: {id}"));
            }
            previous = Some(point.distance);
        }
        let fixed = profile.fixed_profile();
        self.profiles.insert(
            id.to_owned(),
            StoredProfile {
                raw: profile,
                fixed,
            },
        );
        Ok(())
    }
}

fn valid_id(id: &str) -> bool {
    let Some((namespace, path)) = id.split_once(':') else {
        return false;
    };
    !namespace.is_empty()
        && !path.is_empty()
        && namespace
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_.-".contains(&c))
        && path
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_./-".contains(&c))
}

#[cfg(test)]
#[path = "weapon_profiles_tests.rs"]
mod tests;
