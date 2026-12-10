use std::sync::{Arc, LazyLock, RwLock};

use mod_api::*;
use crate::core::titles::{Title, built_in_titles, parse_titles};

static DATA: LazyLock<RwLock<Arc<Vec<Title>>>> = LazyLock::new(|| RwLock::new(Arc::new(built_in_titles())));

struct Reload;

impl ServerReloadListener for Reload {
    fn prepare(&self, context: &ServerReloadContext) -> Result<Box<dyn FnOnce() + Send + 'static>, ReloadResourceError> {
        let mut files: Vec<_> = context.list().filter_map(|id| {
            let text = std::str::from_utf8(context.read(id)?).ok()?;
            Some((id.to_string(), text.to_owned()))
        }).collect();
        files.sort_by(|a, b| a.0.cmp(&b.0));
        let mut titles = std::collections::BTreeMap::new();
        for (id, text) in files {
            match parse_titles(&text) {
                Ok(entries) => for title in entries { titles.insert(title.id.clone(), title); },
                Err(error) => log::warn!("foundry: title data {id}: {error}"),
            }
        }
        let titles = titles.into_values().collect();
        Ok(Box::new(move || *DATA.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(titles)))
    }
}

pub fn add_reload_listener(listeners: &mut dyn ServerReloadListeners) {
    let added = Identifier::parse("foundry_settlements:colonist_titles")
        .ok()
        .zip(FileToIdConverter::json("titles").ok())
        .is_some_and(|(id, files)| listeners.add_listener(id, files, Arc::new(Reload)).is_ok());
    if !added { log::error!("foundry: could not register the title data reload listener"); }
}

pub fn data() -> Arc<Vec<Title>> {
    Arc::clone(&DATA.read().unwrap_or_else(|e| e.into_inner()))
}
