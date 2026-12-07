//! The live flag table (spec 0.2): what hooks read without the state lock. S0 (commit 2 fills it).

use crate::core::animals::{Flags, Owner};
use mod_api::*;
use std::collections::HashMap;
use std::sync::RwLock;

/// Rows by entity id.
static TABLE: RwLock<Option<HashMap<u32, Flags>>> = RwLock::new(None);

/// S0.
pub fn get(entity: u32) -> Flags {
    TABLE.read().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|t| t.get(&entity).cloned()).unwrap_or_default()
}

/// S0 commit 2: the row from the tags and the attachment.
pub fn join(_host: &mut dyn ServerHost, _entity: EntityRef, _kind: &str) {}

/// S0.
pub fn leave(entity: u32) {
    if let Some(t) = TABLE.write().unwrap_or_else(|e| e.into_inner()).as_mut() {
        t.remove(&entity);
    }
}

/// S0 commit 2: tag and row together.
pub fn set_downed(_host: &mut dyn ServerHost, _entity: EntityRef, _on: bool) {}

/// S0 commit 2: tag and row together.
pub fn set_corpse(_host: &mut dyn ServerHost, _entity: EntityRef, _on: bool) {}

/// S0 commit 2: tag and row together.
pub fn set_tamed(_host: &mut dyn ServerHost, _entity: EntityRef, _owner: Option<Owner>) {}

/// S0 commit 2: re-reads tags every 20 ticks for flagged entities.
pub fn tick(_host: &mut dyn ServerHost, _level: LevelRef, _now: u64) {}

/// S0.
pub fn reset() {
    *TABLE.write().unwrap_or_else(|e| e.into_inner()) = None;
}
