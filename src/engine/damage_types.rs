use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, RwLock};

use mod_api::*;

use crate::core::damage_types::{Registry, SourceRegistry};
use crate::core::{body::HitKind, Hit};

/// The reload listener of the damage types; the weapon rows load after it.
pub(super) const PROFILE_LISTENER: &str = "foundry_settlements:damage_types";

struct Data {
    profiles: Arc<Registry>,
    sources: SourceRegistry,
    source_rows: Vec<(String, String, String)>,
}

impl Data {
    fn rebuild_sources(&mut self) {
        let mut sources = SourceRegistry::shipped();
        for (file, id, row) in &self.source_rows {
            if let Err(error) = sources.insert_json(id, row, &self.profiles) {
                log::warn!("foundry: damage source data {file}, source {id}: {error}");
            }
        }
        self.sources = sources;
    }
}

static DATA: LazyLock<RwLock<Data>> = LazyLock::new(|| {
    RwLock::new(Data {
        profiles: Arc::new(Registry::shipped()),
        sources: SourceRegistry::shipped(),
        source_rows: Vec::new(),
    })
});

struct Reload {
    sources: bool,
}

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
                    log::warn!("foundry: damage data {id}: {error}");
                    continue;
                }
            };
            for (key, row) in parsed {
                rows.push((id.to_string(), key, row.to_string()));
            }
        }
        let source_reload = self.sources;
        Ok(Box::new(move || {
            let mut data = DATA.write().unwrap_or_else(|e| e.into_inner());
            if source_reload {
                data.source_rows = rows;
            } else {
                let mut profiles = Registry::shipped();
                for (file, id, row) in rows {
                    if let Err(error) = profiles.insert_json(&id, &row) {
                        log::warn!("foundry: damage type data {file}, profile {id}: {error}");
                    }
                }
                data.profiles = Arc::new(profiles);
            }
            data.rebuild_sources();
        }))
    }
}

pub fn add_reload_listener(listeners: &mut dyn ServerReloadListeners) {
    for (name, folder, sources) in [
        (
            PROFILE_LISTENER,
            "foundry_damage_types",
            false,
        ),
        (
            "foundry_settlements:damage_sources",
            "foundry_damage_sources",
            true,
        ),
    ] {
        let added = Identifier::parse(name)
            .ok()
            .zip(FileToIdConverter::json(folder).ok())
            .is_some_and(|(id, files)| {
                listeners
                    .add_listener(id, files, Arc::new(Reload { sources }))
                    .is_ok()
            });
        if !added {
            log::error!("foundry: could not register {name} reload listener");
        }
    }
}

pub fn snapshot() -> Arc<Registry> {
    Arc::clone(&DATA.read().unwrap_or_else(|e| e.into_inner()).profiles)
}

/// What a hit does to a body: a captured strike keeps the damage type it was given.
pub fn classify(hit: &Hit) -> HitKind {
    let data = DATA.read().unwrap_or_else(|e| e.into_inner());
    if let Some(profile) = hit.struck_as.as_deref().and_then(|id| data.profiles.get(id)) {
        return profile.hit_kind();
    }
    data.sources.classify_native(
        &hit.source,
        hit.weapon.as_deref(),
        hit.attacker.as_deref(),
        &data.profiles,
        &super::weapon_profiles::native_attack_damage_type,
        &super::weapon_profiles::melee_item_damage_type,
    )
}
