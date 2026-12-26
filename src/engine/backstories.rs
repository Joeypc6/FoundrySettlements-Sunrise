//! Loads `data/<ns>/foundry_backstories/*.json` over the shipped stories.

use std::sync::Arc;

use mod_api::*;

use crate::core::backstories::{FOLDER, Registry, publish};

struct Reload;

impl ServerReloadListener for Reload {
    fn prepare(&self, context: &ServerReloadContext) -> Result<Box<dyn FnOnce() + Send + 'static>, ReloadResourceError> {
        let mut stories = Registry::shipped();
        for id in context.list() {
            let Some(bytes) = context.read(id) else { continue };
            let read = std::str::from_utf8(bytes).map_err(|e| e.to_string()).and_then(|json| stories.insert_json(&id.to_string(), json));
            if let Err(error) = read {
                log::warn!("foundry: backstory {id}: {error}");
            }
        }
        Ok(Box::new(move || publish(stories)))
    }
}

pub fn add_reload_listener(listeners: &mut dyn ServerReloadListeners) {
    let added = Identifier::parse("foundry_settlements:backstories")
        .ok()
        .zip(FileToIdConverter::json(FOLDER).ok())
        .is_some_and(|(id, files)| listeners.add_listener(id, files, Arc::new(Reload)).is_ok());
    if !added {
        log::error!("foundry: could not register the backstory reload listener");
    }
}
