use std::collections::BTreeMap;

use serde::Deserialize;

use super::body::Damage;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ArmourCategory {
    Sharp,
    Blunt,
    Heat,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub armour: ArmourCategory,
    pub injury: Damage,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    armour: ArmourCategory,
    injury: Injury,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Injury {
    Cut,
    Stab,
    Bullet,
    Blunt,
    Burn,
    Bite,
}

impl From<Row> for Profile {
    fn from(row: Row) -> Self {
        let injury = match row.injury {
            Injury::Cut => Damage::Cut,
            Injury::Stab => Damage::Stab,
            Injury::Bullet => Damage::Bullet,
            Injury::Blunt => Damage::Blunt,
            Injury::Burn => Damage::Burn,
            Injury::Bite => Damage::Bite,
        };
        Self {
            armour: row.armour,
            injury,
        }
    }
}

#[derive(Default)]
pub struct Registry {
    profiles: BTreeMap<String, Profile>,
}

impl Registry {
    pub fn shipped() -> Self {
        let rows: BTreeMap<String, serde_json::Value> = serde_json::from_str(include_str!(
            "../../data/foundry_settlements/foundry_damage_types/profiles.json"
        ))
        .expect("shipped damage profiles must be valid JSON");
        let mut registry = Self::default();
        for (id, row) in rows {
            registry
                .insert_json(&id, &row.to_string())
                .expect("shipped damage profile must be valid");
        }
        registry
    }

    pub fn get(&self, id: &str) -> Option<&Profile> {
        self.profiles.get(id)
    }

    pub fn insert_json(&mut self, id: &str, json: &str) -> Result<(), String> {
        if !valid_id(id) {
            return Err(format!("invalid namespaced damage profile id: {id}"));
        }
        let row: Row = serde_json::from_str(json).map_err(|error| error.to_string())?;
        self.profiles.insert(id.to_owned(), row.into());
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
#[path = "damage_types_tests.rs"]
mod tests;
