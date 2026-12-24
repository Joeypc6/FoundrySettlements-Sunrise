//! Reload check: copy jade.json to a test datapack as `data/test_pack/foundry_materials/mythril.json`, change a value, run `/reload`, and query `test_pack:mythril` from a fresh `data()` snapshot.

use std::sync::{Arc, LazyLock, RwLock};

use mod_api::*;

use crate::core::goods::{self, Goods};
use crate::core::materials::{FOLDER, MaterialData};

static DATA: LazyLock<RwLock<Arc<MaterialData>>> = LazyLock::new(|| RwLock::new(Arc::new(MaterialData::default())));

struct Reload;

impl ServerReloadListener for Reload {
    fn prepare(&self, context: &ServerReloadContext) -> Result<Box<dyn FnOnce() + Send + 'static>, ReloadResourceError> {
        let files = context.list().filter_map(|id| match std::str::from_utf8(context.read(id)?) {
            Ok(text) => Some((id.namespace(), id.path(), text)),
            Err(e) => {
                log::warn!("foundry: material data {id} is not UTF-8: {e}");
                None
            }
        });
        let (data, problems) = MaterialData::load(files);
        for problem in problems {
            log::warn!("foundry: material data {problem}");
        }
        Ok(Box::new(move || {
            let data = Arc::new(data);
            goods::publish_materials(Arc::clone(&data));
            *DATA.write().unwrap_or_else(|e| e.into_inner()) = data;
        }))
    }
}

struct ReloadGoods;

impl ServerReloadListener for ReloadGoods {
    fn prepare(&self, context: &ServerReloadContext) -> Result<Box<dyn FnOnce() + Send + 'static>, ReloadResourceError> {
        let files = context.list().filter_map(|id| match std::str::from_utf8(context.read(id)?) {
            Ok(text) => Some((id.namespace(), id.path(), text)),
            Err(e) => {
                log::warn!("foundry: goods data {id} is not UTF-8: {e}");
                None
            }
        });
        let (rows, problems) = Goods::load(files);
        for problem in problems {
            log::warn!("foundry: goods data {problem}");
        }
        Ok(Box::new(move || goods::publish_goods(rows)))
    }
}

pub fn add_reload_listener(listeners: &mut dyn ServerReloadListeners) {
    let added = Identifier::parse("foundry_settlements:materials")
        .ok()
        .zip(FileToIdConverter::json(FOLDER).ok())
        .is_some_and(|(id, files)| listeners.add_listener(id, files, Arc::new(Reload)).is_ok());
    if !added {
        log::error!("foundry: could not register the material data reload listener");
    }
    let added = Identifier::parse("foundry_settlements:goods")
        .ok()
        .zip(FileToIdConverter::json(goods::FOLDER).ok())
        .is_some_and(|(id, files)| listeners.add_listener(id, files, Arc::new(ReloadGoods)).is_ok());
    if !added {
        log::error!("foundry: could not register the goods data reload listener");
    }
}

/// Snapshot for querying namespaced IDs; obtain a fresh snapshot after a datapack reload.
pub fn data() -> Arc<MaterialData> {
    Arc::clone(&DATA.read().unwrap_or_else(|e| e.into_inner()))
}
