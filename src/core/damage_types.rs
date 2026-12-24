use std::collections::BTreeMap;

use serde::Deserialize;

use super::body::{Damage, HitKind};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ArmourCategory {
    Sharp,
    Blunt,
    Heat,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Profile {
    pub armour: ArmourCategory,
    pub injury: Damage,
    pub bleed: Option<f32>,
    pub pain: Option<f32>,
    pub organ_reach: Option<bool>,
    pub spread: f32,
    /// Chance that a heavy blow tears off an extremity or cracks another part.
    pub destroy: f32,
    /// Damage factor against mechanical bodies (golems).
    pub mechanical: f32,
}

impl Profile {
    pub fn hit_kind(&self) -> HitKind {
        if self.armour == self.injury.armour_category()
            && self.bleed.is_none()
            && self.pain.is_none()
            && self.organ_reach.is_none()
            && self.spread == 0.0
            && self.destroy == 0.0
            && self.mechanical == 1.0
        {
            HitKind::Wound(self.injury)
        } else {
            HitKind::Profiled(*self)
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    armour: ArmourCategory,
    injury: Injury,
    #[serde(default)]
    bleed: Option<f32>,
    #[serde(default)]
    pain: Option<f32>,
    #[serde(default)]
    organ_reach: Option<bool>,
    #[serde(default)]
    spread: f32,
    #[serde(default)]
    destroy: f32,
    #[serde(default = "one")]
    mechanical: f32,
}

fn one() -> f32 {
    1.0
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
    Scratch,
    Frostbite,
    Bomb,
    Electric,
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
            Injury::Scratch => Damage::Scratch,
            Injury::Frostbite => Damage::Frostbite,
            Injury::Bomb => Damage::Bomb,
            Injury::Electric => Damage::Electric,
        };
        Self {
            armour: row.armour,
            injury,
            bleed: row.bleed,
            pain: row.pain,
            organ_reach: row.organ_reach,
            spread: row.spread,
            destroy: row.destroy,
            mechanical: row.mechanical,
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
        if [row.bleed, row.pain, Some(row.mechanical)]
            .into_iter()
            .flatten()
            .any(|v| !v.is_finite() || v < 0.0)
        {
            return Err("damage multipliers must be finite and nonnegative".into());
        }
        if !row.spread.is_finite() || !(0.0..=0.5).contains(&row.spread) {
            return Err("spread must be finite and between 0 and 0.5".into());
        }
        if !row.destroy.is_finite() || !(0.0..=1.0).contains(&row.destroy) {
            return Err("destroy must be finite and between 0 and 1".into());
        }
        self.profiles.insert(id.to_owned(), row.into());
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
enum SourceRule {
    Profile(SourceProfile),
    Special(SourceSpecial),
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceProfile {
    profile: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceSpecial {
    special: Special,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Special {
    Diffuse,
    Instant,
}

#[derive(Default)]
pub struct SourceRegistry {
    rules: BTreeMap<String, SourceRule>,
}

impl SourceRegistry {
    pub fn shipped() -> Self {
        let rows: BTreeMap<String, serde_json::Value> = serde_json::from_str(include_str!(
            "../../data/foundry_settlements/foundry_damage_sources/sources.json"
        ))
        .expect("shipped damage sources must be valid JSON");
        let profiles = Registry::shipped();
        let mut registry = Self::default();
        for (id, row) in rows {
            registry
                .insert_json(&id, &row.to_string(), &profiles)
                .expect("shipped damage source must be valid");
        }
        registry
    }

    pub fn insert_json(&mut self, id: &str, json: &str, profiles: &Registry) -> Result<(), String> {
        if !valid_id(id) {
            return Err(format!("invalid namespaced damage source id: {id}"));
        }
        let rule: SourceRule = serde_json::from_str(json).map_err(|error| error.to_string())?;
        if let SourceRule::Profile(row) = &rule {
            if !valid_id(&row.profile) || profiles.get(&row.profile).is_none() {
                return Err(format!("unknown damage profile: {}", row.profile));
            }
        }
        self.rules.insert(id.to_owned(), rule);
        Ok(())
    }

    /// Resolve after explicit equipment profiles; on None use damage_kind with the original source, weapon and attacker.
    pub fn resolve(&self, id: &str, profiles: &Registry) -> Option<HitKind> {
        match self.rules.get(id)? {
            SourceRule::Profile(row) => profiles.get(&row.profile).map(Profile::hit_kind),
            SourceRule::Special(row) => Some(match row.special {
                Special::Diffuse => HitKind::Diffuse,
                Special::Instant => HitKind::Instant,
            }),
        }
    }

    pub fn classify(
        &self,
        id: &str,
        weapon: Option<&str>,
        attacker: Option<&str>,
        profiles: &Registry,
    ) -> HitKind {
        self.classify_native(id, weapon, attacker, profiles, &|_| None, &|_| None)
    }

    /// `native` names the damage type of an attacker's bound natural attack (bare mob hit), `item` that of a bound weapon.
    pub fn classify_native(
        &self,
        id: &str,
        weapon: Option<&str>,
        attacker: Option<&str>,
        profiles: &Registry,
        native: &dyn Fn(&str) -> Option<String>,
        item: &dyn Fn(&str) -> Option<String>,
    ) -> HitKind {
        let dependent = matches!(
            id.rsplit(':').next(),
            Some("mob_attack" | "player_attack" | "mob_attack_no_aggro")
        );
        if dependent {
            let bound = match weapon {
                Some(weapon) => item(weapon),
                None => attacker.and_then(native),
            };
            if let Some(profile) = bound.and_then(|damage_type| profiles.get(&damage_type)) {
                return profile.hit_kind();
            }
        }
        if !dependent {
            if let Some(kind) = self.resolve(id, profiles) {
                return kind;
            }
        }
        super::body::damage_kind(id, weapon, attacker)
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
