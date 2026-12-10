use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    item: String,
    profile: String,
}

#[derive(Default)]
pub struct Bindings {
    items: BTreeMap<String, String>,
}

impl Bindings {
    pub fn profile_for_item(&self, item: &str) -> Option<&str> {
        self.items.get(item).map(String::as_str)
    }

    pub fn insert_json(&mut self, json: &str) -> Result<(), String> {
        let rows: Vec<Binding> = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let mut seen = BTreeSet::new();
        for row in &rows {
            if !valid_id(&row.item) || !valid_id(&row.profile) || !seen.insert(&row.item) {
                return Err(format!("invalid weapon binding: {} -> {}", row.item, row.profile));
            }
        }
        for row in rows {
            self.items.insert(row.item, row.profile);
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Registry {
    profiles: BTreeMap<String, Profile>,
    bindings: BTreeMap<String, String>,
}

impl Registry {
    pub fn get(&self, id: &str) -> Option<&Profile> {
        self.profiles.get(id)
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
        let mut seen = BTreeSet::new();
        for row in &rows {
            if !valid_id(&row.item)
                || !valid_id(&row.profile)
                || !self.profiles.contains_key(&row.profile)
                || !seen.insert(&row.item)
            {
                return Err(format!("invalid weapon binding: {} -> {}", row.item, row.profile));
            }
        }
        for row in rows {
            self.bindings.insert(row.item, row.profile);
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
        let profile: Profile = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if !valid_id(&profile.damage_type)
            || !damage_exists(&profile.damage_type)
            || !profile.damage.is_finite()
            || profile.damage <= 0.0
            || !profile.penetration.is_finite()
            || !(0.0..=1.0).contains(&profile.penetration)
            || profile.cooldown_ticks == 0
            || profile.warmup_ticks == Some(0)
            || !profile.range.is_finite()
            || profile.range <= 0.0
        {
            return Err(format!("invalid weapon profile: {id}"));
        }
        let mut previous = None;
        for point in &profile.accuracy {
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
        self.profiles.insert(id.to_owned(), profile);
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
