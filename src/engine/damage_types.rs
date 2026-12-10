use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, RwLock};

use mod_api::*;

use crate::core::damage_types::Registry;

const FOLDER: &str = "foundry_damage_types";
static DATA: LazyLock<RwLock<Arc<Registry>>> = LazyLock::new(|| RwLock::new(Arc::new(Registry::shipped())));

struct Reload;

impl ServerReloadListener for Reload {
    fn prepare(&self, context: &ServerReloadContext) -> Result<Box<dyn FnOnce() + Send + 'static>, ReloadResourceError> {
        let mut registry = Registry::shipped();
        for id in context.list() {
            let Some(bytes) = context.read(id) else { continue };
            let rows: BTreeMap<String, serde_json::Value> = match serde_json::from_slice(bytes) {
                Ok(rows) => rows,
                Err(error) => {
                    log::warn!("foundry: damage type data {id}: {error}");
                    continue;
                }
            };
            for (profile, row) in rows {
                if let Err(error) = registry.insert_json(&profile, &row.to_string()) {
                    log::warn!("foundry: damage type data {id}, profile {profile}: {error}");
                }
            }
        }
        Ok(Box::new(move || {
            *DATA.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(registry);
        }))
    }
}

pub fn add_reload_listener(listeners: &mut dyn ServerReloadListeners) {
    let added = Identifier::parse("foundry_settlements:damage_types")
        .ok()
        .zip(FileToIdConverter::json(FOLDER).ok())
        .is_some_and(|(id, files)| listeners.add_listener(id, files, Arc::new(Reload)).is_ok());
    if !added {
        log::error!("foundry: could not register the damage type data reload listener");
    }
}

pub fn snapshot() -> Arc<Registry> {
    Arc::clone(&DATA.read().unwrap_or_else(|e| e.into_inner()))
}
