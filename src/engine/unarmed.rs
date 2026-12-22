use std::sync::{Arc, LazyLock, RwLock};

use mod_api::*;

use crate::core::unarmed::{FOLDER, Registry};

static FISTS: LazyLock<RwLock<Arc<Registry>>> =
    LazyLock::new(|| RwLock::new(Arc::new(Registry::shipped())));

pub fn snapshot() -> Arc<Registry> {
    Arc::clone(&FISTS.read().unwrap_or_else(|e| e.into_inner()))
}

struct Reload;

impl ServerReloadListener for Reload {
    fn prepare(
        &self,
        context: &ServerReloadContext,
    ) -> Result<Box<dyn FnOnce() + Send + 'static>, ReloadResourceError> {
        let mut fists = Registry::shipped();
        for id in context.list() {
            let Some(bytes) = context.read(id) else {
                continue;
            };
            let result = std::str::from_utf8(bytes)
                .map_err(|e| e.to_string())
                .and_then(|json| fists.insert_json(&id.to_string(), json));
            if let Err(error) = result {
                log::warn!("foundry: body part {id}: {error}");
            }
        }
        Ok(Box::new(move || {
            *FISTS.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(fists)
        }))
    }
}

pub fn add_reload_listener(listeners: &mut dyn ServerReloadListeners) {
    let added = Identifier::parse("foundry_settlements:body_parts")
        .ok()
        .zip(FileToIdConverter::json(FOLDER).ok())
        .is_some_and(|(id, files)| listeners.add_listener(id, files, Arc::new(Reload)).is_ok());
    if !added {
        log::error!("foundry: could not register body parts reload listener");
    }
}
