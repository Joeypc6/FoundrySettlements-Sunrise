use std::sync::{Arc, LazyLock, RwLock};

use mod_api::*;

use crate::core::ui::data_tabs::{DataTabs, FOLDER};

static DATA: LazyLock<RwLock<Arc<DataTabs>>> = LazyLock::new(Default::default);

struct Reload;

impl ServerReloadListener for Reload {
    fn prepare(&self, context: &ServerReloadContext) -> Result<Box<dyn FnOnce() + Send + 'static>, ReloadResourceError> {
        let files = context
            .list()
            .filter_map(|id| {
                let text = std::str::from_utf8(context.read(id)?).ok()?;
                Some((id.to_string(), text.to_owned()))
            })
            .collect();
        let (tabs, errors) = DataTabs::load(files);
        for error in errors {
            log::warn!("foundry: data tab {error}");
        }
        Ok(Box::new(move || *DATA.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(tabs)))
    }
}

pub fn add_reload_listener(listeners: &mut dyn ServerReloadListeners) {
    let added = Identifier::parse("foundry_settlements:data_tabs")
        .ok()
        .zip(FileToIdConverter::json(FOLDER).ok())
        .is_some_and(|(id, files)| listeners.add_listener(id, files, Arc::new(Reload)).is_ok());
    if !added {
        log::error!("foundry: could not register the data tab reload listener");
    }
}

pub fn snapshot() -> Arc<DataTabs> {
    Arc::clone(&DATA.read().unwrap_or_else(|e| e.into_inner()))
}
