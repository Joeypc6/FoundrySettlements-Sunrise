use std::sync::{Arc, LazyLock, RwLock};

use mod_api::*;

use crate::core::weapon_profiles::{Bindings, Profile, Registry};

static PROFILES: LazyLock<RwLock<Arc<Registry>>> = LazyLock::new(|| RwLock::new(Arc::new(Registry::default())));
static BINDINGS: LazyLock<RwLock<Arc<Bindings>>> = LazyLock::new(|| RwLock::new(Arc::new(Bindings::default())));

struct ProfileReload;
struct BindingReload;

impl ServerReloadListener for ProfileReload {
    fn prepare(&self, context: &ServerReloadContext) -> Result<Box<dyn FnOnce() + Send + 'static>, ReloadResourceError> {
        let mut profiles = Registry::default();
        for id in context.list() {
            let Some(bytes) = context.read(id) else { continue };
            let result = std::str::from_utf8(bytes).map_err(|e| e.to_string())
                .and_then(|json| profiles.insert_json(&id.to_string(), json, |_| true));
            if let Err(error) = result {
                log::warn!("foundry: weapon profile {id}: {error}");
            }
        }
        Ok(Box::new(move || {
            *PROFILES.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(profiles);
        }))
    }
}

impl ServerReloadListener for BindingReload {
    fn prepare(&self, context: &ServerReloadContext) -> Result<Box<dyn FnOnce() + Send + 'static>, ReloadResourceError> {
        let mut bindings = Bindings::default();
        for id in context.list() {
            let Some(bytes) = context.read(id) else { continue };
            let result = std::str::from_utf8(bytes).map_err(|e| e.to_string())
                .and_then(|json| bindings.insert_json(json));
            if let Err(error) = result {
                log::warn!("foundry: weapon bindings {id}: {error}");
            }
        }
        Ok(Box::new(move || {
            *BINDINGS.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(bindings);
        }))
    }
}

pub fn add_reload_listeners(listeners: &mut dyn ServerReloadListeners) {
    for (name, folder, listener) in [
        ("foundry_settlements:weapon_profiles", "foundry_weapons", Arc::new(ProfileReload) as Arc<dyn ServerReloadListener>),
        ("foundry_settlements:weapon_bindings", "foundry_weapon_bindings", Arc::new(BindingReload) as Arc<dyn ServerReloadListener>),
    ] {
        let added = Identifier::parse(name).ok().zip(FileToIdConverter::json(folder).ok())
            .is_some_and(|(id, files)| listeners.add_listener(id, files, listener).is_ok());
        if !added {
            log::error!("foundry: could not register {name} reload listener");
        }
    }
}

pub fn resolved_equipment_stats(item: &str) -> Option<(Profile, crate::core::damage_types::Profile)> {
    let profiles = Arc::clone(&PROFILES.read().unwrap_or_else(|e| e.into_inner()));
    let bindings = Arc::clone(&BINDINGS.read().unwrap_or_else(|e| e.into_inner()));
    let damage = super::damage_types::snapshot();
    resolve(item, &profiles, &bindings, &damage)
}

fn resolve(item: &str, profiles: &Registry, bindings: &Bindings, damage: &crate::core::damage_types::Registry) -> Option<(Profile, crate::core::damage_types::Profile)> {
    let profile = profiles.get(bindings.profile_for_item(item)?)?;
    Some((profile.clone(), damage.get(&profile.damage_type)?.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_native_bindings_preserve_vanilla_melee_ranking() {
        let damage = crate::core::damage_types::Registry::shipped();
        let mut profiles = Registry::default();
        for (name, json) in [
            ("vanilla_melee_cut", include_str!("../../data/foundry_settlements/foundry_weapons/vanilla_melee_cut.json")),
            ("vanilla_melee_stab", include_str!("../../data/foundry_settlements/foundry_weapons/vanilla_melee_stab.json")),
            ("vanilla_melee_blunt", include_str!("../../data/foundry_settlements/foundry_weapons/vanilla_melee_blunt.json")),
            ("vanilla_ranged_stab", include_str!("../../data/foundry_settlements/foundry_weapons/vanilla_ranged_stab.json")),
        ] {
            profiles.insert_json(&format!("foundry_settlements:{name}"), json, |id| damage.get(id).is_some()).unwrap();
        }
        let json = include_str!("../../data/foundry_settlements/foundry_weapon_bindings/vanilla.json");
        let rows: Vec<serde_json::Value> = serde_json::from_str(json).unwrap();
        assert_eq!(rows.len(), 46);
        let mut bindings = Bindings::default();
        for row in &rows {
            let item = row["item"].as_str().unwrap();
            assert!(resolve(item, &profiles, &bindings, &damage).is_none(), "{item}");
        }
        bindings.insert_json(json).unwrap();
        for row in &rows {
            let item = row["item"].as_str().unwrap();
            let profile = row["profile"].as_str().unwrap();
            assert_eq!(bindings.profile_for_item(item), Some(profile));
            assert!(profiles.raw_profile(profile).is_some(), "{item}");
            assert!(profiles.get(profile).is_none(), "{item}");
            assert!(resolve(item, &profiles, &bindings, &damage).is_none(), "{item}");
        }
    }

    #[test]
    fn exact_bindings_resolve_only_with_current_profile_and_damage_type() {
        let mut profiles = Registry::default();
        let mut bindings = Bindings::default();
        bindings.insert_json(r#"[{"item":"other:item","profile":"other:weapon"}]"#).unwrap();
        let damage = crate::core::damage_types::Registry::shipped();
        assert!(resolve("other:item", &profiles, &bindings, &damage).is_none());
        profiles.insert_json("other:weapon", r#"{"damage":4,"damage_type":"other:damage","penetration":0,"cooldown_ticks":2,"range":1,"accuracy":[]}"#, |_| true).unwrap();
        assert!(resolve("other:item", &profiles, &bindings, &damage).is_none());
        let mut damage = crate::core::damage_types::Registry::shipped();
        damage.insert_json("other:damage", r#"{"armour":"sharp","injury":"cut"}"#).unwrap();
        assert_eq!(resolve("other:item", &profiles, &bindings, &damage).unwrap().0.damage, 4.0);
        assert!(resolve("other:item_extra", &profiles, &bindings, &damage).is_none());
        assert!(resolve("other:item", &Registry::default(), &bindings, &damage).is_none());
        assert!(resolve("other:item", &profiles, &Bindings::default(), &damage).is_none());
    }
}
