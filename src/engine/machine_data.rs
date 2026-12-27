//! #706: loads the machine rows of `data/<namespace>/foundry_machines`, so a pack or mod adds a machine by data.

use std::sync::{Arc, LazyLock, RwLock};

use mod_api::*;

use crate::core::recipes::machines::Machines;

static LIVE: LazyLock<RwLock<Arc<Machines>>> =
    LazyLock::new(|| RwLock::new(Arc::clone(Machines::builtin())));

/// The rows of the last reload.
pub fn live() -> Arc<Machines> {
    Arc::clone(&LIVE.read().unwrap_or_else(|e| e.into_inner()))
}

pub(super) fn publish(table: Machines) {
    *LIVE.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(table);
}

struct Reload;

impl ServerReloadListener for Reload {
    fn prepare(
        &self,
        context: &ServerReloadContext,
    ) -> Result<Box<dyn FnOnce() + Send + 'static>, ReloadResourceError> {
        let mut table = Machines::default();
        for id in context.list() {
            let Some(bytes) = context.read(id) else {
                continue;
            };
            let result = std::str::from_utf8(bytes)
                .map_err(|e| e.to_string())
                .and_then(|json| table.insert_json(json));
            if let Err(error) = result {
                log::warn!("foundry: machine rows {id}: {error}");
            }
        }
        Ok(Box::new(move || publish(table)))
    }
}

pub fn add_reload_listener(listeners: &mut dyn ServerReloadListeners) {
    let added = Identifier::parse("foundry_settlements:machines")
        .ok()
        .zip(FileToIdConverter::json("foundry_machines").ok())
        .is_some_and(|(id, files)| listeners.add_listener(id, files, Arc::new(Reload)).is_ok());
    if !added {
        log::error!("foundry: could not register the machine rows reload listener");
    }
}
