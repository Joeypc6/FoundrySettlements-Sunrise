use std::sync::Arc;

use mod_api::*;
use crate::core::titles::{parse_titles, set_data};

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
        Ok(Box::new(move || set_data(titles)))
    }
}

pub fn add_reload_listener(listeners: &mut dyn ServerReloadListeners) {
    let added = Identifier::parse("foundry_settlements:colonist_titles")
        .ok()
        .zip(FileToIdConverter::json("titles").ok())
        .is_some_and(|(id, files)| listeners.add_listener(id, files, Arc::new(Reload)).is_ok());
    if !added { log::error!("foundry: could not register the title data reload listener"); }
}
